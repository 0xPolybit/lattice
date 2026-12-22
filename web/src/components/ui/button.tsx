import { cva, type VariantProps } from "class-variance-authority";
import type { ComponentProps } from "react";
import { cn } from "@/lib/utils";

/** shadcn/ui's button, with this project's pill shape. Use `buttonVariants` to style a link. */
export const buttonVariants = cva(
  "press inline-flex cursor-pointer items-center justify-center gap-2 rounded-full border font-semibold whitespace-nowrap no-underline transition-[filter,background-color,scale]",
  {
    variants: {
      variant: {
        default: "border-transparent bg-primary text-primary-foreground hover:brightness-105",
        outline: "border-border bg-card text-foreground hover:bg-secondary",
      },
      size: { default: "h-11 px-5 text-[0.95rem]", sm: "h-9 px-4 text-sm" },
    },
    defaultVariants: { variant: "default", size: "default" },
  },
);

export function Button({
  className,
  variant,
  size,
  ...props
}: ComponentProps<"button"> & VariantProps<typeof buttonVariants>) {
  return <button className={cn(buttonVariants({ variant, size }), className)} type="button" {...props} />;
}
