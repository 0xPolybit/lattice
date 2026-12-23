import { cva, type VariantProps } from "class-variance-authority";
import type { ComponentProps } from "react";
import { cn } from "@/lib/utils";

/** shadcn/ui's button, with this project's shape. Use `buttonVariants` to style a link. */
export const buttonVariants = cva(
  "press inline-flex cursor-pointer items-center justify-center gap-2 rounded-[10px] font-semibold whitespace-nowrap no-underline transition-[filter,background-color,scale]",
  {
    variants: {
      variant: {
        default: "bg-primary text-primary-foreground hover:brightness-105",
        secondary: "bg-secondary text-foreground hover:brightness-95 dark:hover:brightness-125",
      },
      size: { default: "h-10 px-4 text-[0.95rem]", sm: "h-8 px-3 text-sm" },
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
